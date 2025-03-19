from geomdl import BSpline, fitting, operations
import numpy as np
import matplotlib.pyplot as plt
import time
import math
import os

def mouse_wheel_zoom(canvas, ax):
    """Enable zooming with the mouse wheel."""
    def zoom_function(event):
        # Ignore zoom if cursor is outside plot
        if event.xdata is None or event.ydata is None:
            return
            
        # Set zoom factor based on scroll direction
        zoom = 1.2 if event.button == 'down' else 1/1.2 if event.button == 'up' else 1
        
        # Get current axis limits
        xlim, ylim = ax.get_xlim(), ax.get_ylim()
        
        # Calculate position ratios
        x_ratio = (event.xdata - xlim[0]) / (xlim[1] - xlim[0])
        y_ratio = (event.ydata - ylim[0]) / (ylim[1] - ylim[0])
        
        # Set new axis limits
        new_width = (xlim[1] - xlim[0]) * zoom
        new_height = (ylim[1] - ylim[0]) * zoom
        ax.set_xlim([event.xdata - x_ratio * new_width, event.xdata + (1-x_ratio) * new_width])
        ax.set_ylim([event.ydata - y_ratio * new_height, event.ydata + (1-y_ratio) * new_height])
        
        canvas.draw_idle()
        
    canvas.mpl_connect('scroll_event', zoom_function)

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        list: List of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return points

def plot(points, curve):
    curve.delta = 0.0001
    evalpts = np.array(curve.evalpts)
    ctrlpts = np.array(curve.ctrlpts)
    pts = np.array(points)

    point_to_curve_distances = operations.point_curve_distance_batch(obj=curve, points=points)
    rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))
    
    # Plot points together on the same graph
    fig = plt.figure(figsize=(10, 8), dpi=96)
    ax = fig.add_subplot(111)

    plt.plot(
        evalpts[:, 0],
        evalpts[:, 1],
        color="black",
        linestyle="-",
        )
    plt.plot(
        ctrlpts[:, 0],
        ctrlpts[:, 1],
        color="grey",
        alpha=0.5,
        linestyle="--",
        marker="o",
        markersize=5
        )
    plt.plot(
        pts[:, 0],
        pts[:, 1],
        linestyle="",
        color="red",
        marker="o",
        markersize=2
        )
    
    # Plot distance vectors
    for i, point_to_curve_distances in enumerate(point_to_curve_distances):
        # Extract original point and distance vector
        original_point = points[i]
        closest_point = point_to_curve_distances[2]
        
        # Draw a line from the original point to original point + vector
        plt.plot(
            [original_point[0], closest_point[0]],
            [original_point[1], closest_point[1]],
            color='blue', alpha=0.7, linewidth=1
        )
    
    plt.title(f"Number of Control Points = {curve.ctrlpts_size}, Degree = {curve.degree}, RMS Error = {rms_error}")
    plt.axis('equal')
    plt.tight_layout()
    
    # Apply mouse wheel zoom functionality
    mouse_wheel_zoom(fig.canvas, ax)
    
    plt.show()


def main():
    # points = load_airfoil_dat("PW 2019 3m.dat")
    points = load_airfoil_dat("AG34.dat")
    # points = ((0, 0), (3, 4), (-1, 4), (-4, 0), (-4, -3))
    
    degree = 3
    interpol_curve = fitting.interpolate_curve(points, degree=degree)
    print(interpol_curve._control_points_size)
    point_to_curve_distances = operations.point_curve_distance_batch(obj=interpol_curve, points=points)
    rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))
    print(f"RMS Error: {rms_error}")

    point_to_curve_distances = []    

    for number_of_control_points in range(max(4, degree+1), interpol_curve.ctrlpts_size):
            # degree = number_of_control_points - 1
            degree = degree

            # Do global curve approximation
            start_time = time.time()
            curve = fitting.approximate_curve_by_distance(
                points=points,
                degree=degree,
                ctrlpts_size=number_of_control_points,
                optimizer='DIFFERENTIAL_EVOLUTION',
                init_method='uniform',
                verbose=2,
                )
            end_time = time.time()
            duration = end_time - start_time
            # print(f"Time taken for {number_of_control_points} control points: {duration} seconds")

            point_to_curve_distances = operations.point_curve_distance_batch(obj=curve, points=points)
            rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(points))

            # Prepare points
            curve.delta = 0.0001
            evalpts = np.array(curve.evalpts)
            ctrlpts = np.array(curve.ctrlpts)
            pts = np.array(points)
                        
            # Save to a file - using number of control points in filename
            path = './AG34/scipy DIFFERENTIAL_EVOLUTION uniform tmatch/'
            if not os.path.exists(path):
                os.makedirs(path)
            with open(f'{path}curve_data_{number_of_control_points}.txt', 'w') as f:
                f.write(f"Number of control points: {number_of_control_points}\n")
                f.write(f"Degree: {degree}\n")
                f.write(f"Error: {rms_error}\n")
                f.write(f"Duration: {duration} seconds\n")
                f.write("Control points:\n")
                for point in curve.ctrlpts:
                    f.write(f"  {point}\n")
                f.write("Knots:\n")
                f.write(f"  {curve.knotvector}\n")
                if hasattr(curve, 'weights'):
                    f.write("Weights:\n")
                    f.write(f"  {curve.weights}\n")
            
            str = f"{number_of_control_points} {rms_error} {duration}"
            str.replace(".", ",")
            print(str)
            
            # Plot the curve
            # plot(points, curve)

if __name__ == '__main__':
    main()